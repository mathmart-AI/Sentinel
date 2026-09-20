'use strict';

const PROFILES = [
  {
    id: 'Full', name: 'Full', icon: '🔥', color: '#f59e0b',
    description: 'Maintenance générale complète, hors profil Gaming',
    details: 'DISM, SFC, SMART, CIS, IOC, Updates, Cleanup, Defrag, Network',
    estimate: '20-60 min'
  },
  {
    id: 'Quick', name: 'Quick', icon: '⚡', color: '#00d4aa',
    description: 'Analyse rapide sans MAJ ni défrag',
    details: 'Intégrité, SMART, Sécurité, Performance, Nettoyage',
    estimate: '5-15 min'
  },
  {
    id: 'Security', name: 'Security', icon: '🛡️', color: '#ef4444',
    description: 'Audit de sécurité ciblé',
    details: 'CIS Benchmark, IOC Detection, Defender, Firewall, Tâches planifiées',
    estimate: '3-10 min'
  },
  {
    id: 'Gaming', name: 'Gaming', icon: '🎮', color: '#22d3ee',
    description: 'Audit, optimisation réversible ou restauration',
    details: 'Game Mode, plan d’alimentation et capture — Defender, VBS, HAGS et Xbox non modifiés',
    estimate: '1-5 min'
  },
  {
    id: 'DryRun', name: 'Dry Run', icon: '🧪', color: '#a78bfa',
    description: 'Simulation complète, aucune modification',
    details: 'Exécute tout sans rien modifier — idéal pour tester',
    estimate: '5-15 min'
  },
  {
    id: 'Custom', name: 'Custom', icon: '⚙️', color: '#60a5fa',
    description: 'Choix manuel des options',
    details: 'Configurez exactement ce que vous voulez exécuter',
    estimate: 'Variable'
  }
];

module.exports = PROFILES;
